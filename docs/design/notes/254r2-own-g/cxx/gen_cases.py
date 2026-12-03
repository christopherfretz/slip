#!/usr/bin/env python3
"""Design 254r2 C++ proofs. Writes each case's images and checks them with clang++-19.
Lists: owned `.`, rebuilt `gen`, read-only `dep`; relocate legacy => ::acme.
A rebuilt or read-only file is byte-identical in every image of a case."""
import os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__))
CXX = "/usr/bin/clang++-19"
cases = []
def case(name, expect, images, link=False, tu="a.cpp"):
    cases.append((name, expect, images, link, tu))

API = "#pragma once\nnamespace legacy { int fr(int); int mv(); }\n"
API_M = "#pragma once\nnamespace acme { int fr(int); int mv(); }\n"
API_S = "#pragma once\nnamespace legacy { int fr(int); }\nnamespace acme { int mv(); }\n"
for tag, g in [
    ("tu_class", '#pragma once\n#include "api.h"\nstruct G { friend int legacy::fr(int); };\n'),
    ("tu_class_template", '#pragma once\n#include "api.h"\ntemplate <class T> struct GT { friend int legacy::fr(int); };\n'),
    ("other_ns_class", '#pragma once\n#include "api.h"\nnamespace other { struct G { friend int ::legacy::fr(int); }; }\n'),
]:
    case("d01_friend_" + tag, {"pre": True, "post_move": False, "post_stay": True}, {
        "pre": {"api.h": API, "gen/f.h": g, "a.cpp": '#include "gen/f.h"\nnamespace legacy { int fr(int x) { return x; } int mv() { return 2; } }\nint main() { return legacy::fr(1) + legacy::mv(); }\n'},
        "post_move": {"api.h": API_M, "gen/f.h": g, "a.cpp": '#include "gen/f.h"\nnamespace acme { int fr(int x) { return x; } int mv() { return 2; } }\nint main() { return acme::fr(1) + acme::mv(); }\n'},
        "post_stay": {"api.h": API_S, "gen/f.h": g, "a.cpp": '#include "gen/f.h"\nnamespace legacy { int fr(int x) { return x; } }\nnamespace acme { int mv() { return 2; } }\nint main() { return legacy::fr(1) + acme::mv(); }\n'},
    })

T = "#pragma once\nnamespace legacy { template <class T> int kf(T) { return 2; } template <class T> struct KT { int m() { return 0; } }; struct S { int m(); }; int mv(); }\n"
T_M = T.replace("namespace legacy", "namespace acme")
T_S = "#pragma once\nnamespace legacy { template <class T> int kf(T) { return 2; } template <class T> struct KT { int m() { return 0; } }; struct S { int m(); }; }\nnamespace acme { int mv(); }\n"
def tcase(name, gen_rel, gen_text, a_mid, expect_move=False):
    a = lambda ns_mv, ns_k: '#include "api.h"\n' + a_mid + 'namespace %s { int mv() { return 2; } }\nint main() { return %s::kf(1) + %s::mv(); }\n' % (ns_mv, ns_k, ns_mv)
    case(name, {"pre": True, "post_move": expect_move, "post_stay": True}, {
        "pre": {"api.h": T, gen_rel: gen_text, "a.cpp": a("legacy", "legacy")},
        "post_move": {"api.h": T_M, gen_rel: gen_text, "a.cpp": a("acme", "acme")},
        "post_stay": {"api.h": T_S, gen_rel: gen_text, "a.cpp": a("acme", "legacy")},
    })
tcase("d02_fn_template_explicit_instantiation_tu_scope", "gen/inst.inc", "template int legacy::kf<int>(int);\n", '#include "gen/inst.inc"\n')
tcase("d02b_class_template_explicit_instantiation_tu_scope", "gen/inst.inc", "template struct legacy::KT<int>;\n", '#include "gen/inst.inc"\n')
tcase("d02c_extern_template_tu_scope", "gen/inst.inc", "extern template int legacy::kf<long>(long);\n", '#include "gen/inst.inc"\n')
tcase("d03_unqualified_instantiation_in_rebuilt_root", "gen/inst.h", "namespace legacy { template int kf<int>(int); template struct KT<int>; }\n", '#include "gen/inst.h"\n')
tcase("d08_dependent_friend_member", "gen/f.h", "template <class T> struct G { friend int legacy::KT<T>::m(); };\n", '#include "gen/f.h"\n')
tcase("d09_friend_class", "gen/f.h", "struct G { friend struct legacy::S; };\n", '#include "gen/f.h"\n')
tcase("d09b_dependent_friend_fn", "gen/f.h", "template <class T> struct G { friend int legacy::kf<T>(T); };\n", '#include "gen/f.h"\n')

# d04 (MF-2): an opening written in a rebuilt FILE whose name comes from an owned / read-only macro.
for tag, macf in [("owned_macro", "n.h"), ("readonly_macro", "dep/n.h")]:
    g = '#pragma once\n#include "%s"\nnamespace LNAME { int h2(); }\n' % macf
    n = "#pragma once\n#define LNAME legacy\n"
    case("d04_rebuilt_file_opening_named_by_" + tag, {"pre": True, "post_move": False, "post_stay": True}, {
        "pre": {macf: n, "gen/x.h": g, "a.cpp": '#include "gen/x.h"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\nint main() { return legacy::h2() + legacy::mv(); }\n', "b.cpp": '#include "gen/x.h"\nint b() { return legacy::h2(); }\n'},
        # the macro body is never edited, gen is never edited: a move of h2 defines acme::h2 and leaves legacy::h2 undefined
        "post_move": {macf: n, "gen/x.h": g, "a.cpp": '#include "gen/x.h"\nnamespace acme { int h2() { return 1; } int mv() { return 2; } }\nint main() { return acme::h2() + acme::mv(); }\n', "b.cpp": '#include "gen/x.h"\nint b() { return legacy::h2(); }\n'},
        "post_stay": {macf: n, "gen/x.h": g, "a.cpp": '#include "gen/x.h"\nnamespace legacy { int h2() { return 1; } }\nnamespace acme { int mv() { return 2; } }\nint main() { return legacy::h2() + acme::mv(); }\n', "b.cpp": '#include "gen/x.h"\nint b() { return legacy::h2(); }\n'},
    }, link=True, tu="a.cpp b.cpp")

# d05 (Q2): keyword-only opening: `namespace` from a rebuilt macro, the name an owned file token.
for tag, kw in [("plain", "#define NS namespace\n"), ("inline", "#define NS inline namespace\n")]:
    outer = ("namespace outer { ", " }") if tag == "inline" else ("", "")
    pre = '#include "gen/kw.h"\n%sNS legacy { inline int g() { return 1; } }%s\nint main() { return %slegacy::g(); }\n' % (outer[0], outer[1], "outer::" if tag == "inline" else "")
    case("d05_keyword_only_opening_" + tag, {"pre": True, "post_move": True}, {
        "pre": {"gen/kw.h": "#pragma once\n" + kw, "a.cpp": pre},
        "post_move": {"gen/kw.h": "#pragma once\n" + kw, "a.cpp": pre.replace("legacy", "acme")},
    })

# d06: a rebuilt fragment inside an OWNED opening whose declarator spells `legacy::` itself.
S6 = "#pragma once\nnamespace legacy { struct S { int m(); }; int mv(); }\n"
case("d06_rebuilt_fragment_qualified_through_from_inside_owned_opening", {"pre": True, "post_move": False, "post_stay": True}, {
    "pre": {"api.h": S6, "gen/frag.inc": "int legacy::S::m() { return 2; }\n", "a.cpp": '#include "api.h"\nnamespace legacy {\n#include "gen/frag.inc"\nint mv() { return 1; }\n}\nint main() { return legacy::mv(); }\n'},
    "post_move": {"api.h": S6.replace("legacy", "acme"), "gen/frag.inc": "int legacy::S::m() { return 2; }\n", "a.cpp": '#include "api.h"\nnamespace acme {\n#include "gen/frag.inc"\nint mv() { return 1; }\n}\nint main() { return acme::mv(); }\n'},
    "post_stay": {"api.h": "#pragma once\nnamespace legacy { struct S { int m(); }; }\nnamespace acme { int mv(); }\n", "gen/frag.inc": "int legacy::S::m() { return 2; }\n", "a.cpp": '#include "api.h"\nnamespace legacy {\n#include "gen/frag.inc"\n}\nnamespace acme {\nint mv() { return 1; }\n}\nint main() { return acme::mv(); }\n'},
})

# d07: a qualifier that is a namespace ALIAS is a reference, not a binding token: retargeting the
# owned alias keeps the untouched rebuilt text right, so S1g would over-hold (K2 / 195-K decides).
case("d07_alias_qualifier_is_a_reference", {"pre": True, "post_alias_retargeted": True, "post_alias_kept": False}, {
    "pre": {"api.h": "#pragma once\nnamespace legacy { int q(); }\nnamespace L = legacy;\n", "gen/q.inc": "int L::q() { return 1; }\n", "a.cpp": '#include "api.h"\n#include "gen/q.inc"\nint main() { return legacy::q(); }\n'},
    "post_alias_retargeted": {"api.h": "#pragma once\nnamespace acme { int q(); }\nnamespace L = acme;\n", "gen/q.inc": "int L::q() { return 1; }\n", "a.cpp": '#include "api.h"\n#include "gen/q.inc"\nint main() { return acme::q(); }\n'},
    "post_alias_kept": {"api.h": "#pragma once\nnamespace acme { int q(); }\nnamespace legacy {}\nnamespace L = legacy;\n", "gen/q.inc": "int L::q() { return 1; }\n", "a.cpp": '#include "api.h"\n#include "gen/q.inc"\nint main() { return acme::q(); }\n'},
})

# d10: an unqualified friend in a rebuilt root naming an entity declared in an owned opening: a move
# compiles and silently declares another function (meaning changed): the fold must hold, verify must reject.
G10 = '#pragma once\n#include "api.h"\nnamespace legacy { struct G { friend int fr(int); private: int secret = 7; }; }\n'
case("d10_unqualified_friend_in_rebuilt_root", {"pre": True, "post_move": False, "post_stay": True}, {
    "pre": {"api.h": API, "gen/g.h": G10, "a.cpp": '#include "gen/g.h"\nnamespace legacy { int fr(int) { return G().secret; } int mv() { return 2; } }\nint main() { return legacy::fr(1) + legacy::mv(); }\n'},
    "post_move": {"api.h": API_M, "gen/g.h": G10, "a.cpp": '#include "gen/g.h"\nnamespace acme { int fr(int) { return legacy::G().secret; } int mv() { return 2; } }\nint main() { return acme::fr(1) + acme::mv(); }\n'},
    "post_stay": {"api.h": API_S, "gen/g.h": G10, "a.cpp": '#include "gen/g.h"\nnamespace legacy { int fr(int) { return G().secret; } }\nnamespace acme { int mv() { return 2; } }\nint main() { return legacy::fr(1) + acme::mv(); }\n'},
})

bad = 0
out = []
for name, expect, images, link, tu in cases:
    for img, files in images.items():
        root = os.path.join(HERE, name, img)
        for rel, text in files.items():
            p = os.path.join(root, rel)
            os.makedirs(os.path.dirname(p), exist_ok=True)
            open(p, "w").write(text)
        cmd = [CXX, "-std=c++20", "-I", "."] + (["-o", "/dev/null"] if link else ["-fsyntax-only"]) + tu.split()
        r = subprocess.run(cmd, cwd=root, capture_output=True, text=True)
        ok = r.returncode == 0
        first = next((l for l in r.stderr.splitlines() if "error" in l), "")
        flag = "" if ok == expect[img] else "  <-- UNEXPECTED"
        bad += ok != expect[img]
        out.append("%-70s %-22s %s%s%s" % (name, img, "compiles" if ok else "rejected", (": " + first) if first else "", flag))
out.append("%d unexpected" % bad)
open(os.path.join(HERE, "results.txt"), "w").write("\n".join(out) + "\n")
print("\n".join(out))
sys.exit(1 if bad else 0)
