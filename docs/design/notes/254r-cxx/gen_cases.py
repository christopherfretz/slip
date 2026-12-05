#!/usr/bin/env python3
# Writes the proof cases of design 254r and checks each image with clang++-19.
# Lists in every case: owned ".", rebuilt "gen", read-only "dep".
# relocate legacy => ::acme.  Image names: pre, post_move (the declaration
# moves; rebuilt/read-only text untouched), post_stay (the design's answer
# when it is a stay), post_other (see the note).
import os, subprocess, sys
ROOT = os.path.dirname(os.path.abspath(__file__))
CASES = {}
def case(name, images, flags=(), expect=None):
    CASES[name] = (images, list(flags), expect or {})

API_PRE  = "namespace legacy { int q(); int mv(); }\n"
API_MOVE = "namespace acme { int q(); int mv(); }\n"
API_STAY = "namespace legacy { int q(); }\nnamespace acme { int mv(); }\n"
MV_PRE   = "namespace legacy { int mv() { return 2; } }\n"
MV_POST  = "namespace acme { int mv() { return 2; } }\n"

def std(name, macro_dir, macro_text, use, flags=(), inc=True, extra_own=""):
    hdr = f'#include "{macro_dir}/m.h"\n' if inc else ""
    a = lambda mv: '#include "api.h"\n' + hdr + extra_own + use + "\n" + mv
    case(name, {
        "pre":       {"api.h": API_PRE,  f"{macro_dir}/m.h": macro_text, "a.cpp": a(MV_PRE)},
        "post_move": {"api.h": API_MOVE, f"{macro_dir}/m.h": macro_text, "a.cpp": a(MV_POST)},
        "post_stay": {"api.h": API_STAY, f"{macro_dir}/m.h": macro_text, "a.cpp": a(MV_POST)},
    }, flags, {"pre": True, "post_move": False, "post_stay": True})

# 1. WA-A: the whole definition in a rebuilt macro body, expanded in owned code.
std("c01_rebuilt_macro_whole_definition", "gen",
    "#define DEF_Q int legacy::q() { return 1; }\n", "DEF_Q")
# 2. the rebuilt macro supplies only the qualifier.
std("c02_rebuilt_macro_qualifier_only", "gen",
    "#define LNS legacy::\n", "int LNS q() { return 1; }")
# 3. function-like: qualifier in the rebuilt body, name from an owned argument.
std("c03_rebuilt_fnlike_qualifier_in_body_name_from_arg", "gen",
    "#define DEFN(n) int legacy::n() { return 1; }\n", "DEFN(q)")
# 5. the macro's text is in a rebuilt file reached through -include.
std("c05_forced_include_rebuilt_macro", "gen",
    "#define DEF_Q int legacy::q() { return 1; }\n", "DEF_Q",
    flags=["-include", "gen/m.h"], inc=False)
# 6a. nested: a rebuilt macro whose qualifier comes from another rebuilt macro.
std("c06a_nested_rebuilt_in_rebuilt", "gen",
    "#define INNER legacy\n#define DEF_Q int INNER::q() { return 1; }\n", "DEF_Q")
# 6b. nested: an owned macro whose body names the rebuilt macro.
std("c06b_nested_owned_wraps_rebuilt", "gen",
    "#define DEF_Q int legacy::q() { return 1; }\n", "WRAP",
    extra_own="#define WRAP DEF_Q\n")
# 6c. nested: a rebuilt pass-through macro, the text is the owned argument.
#     Here the qualifier is an owned file token (an argument): not S1g.
case("c06c_rebuilt_passthrough_owned_argument", {
    "pre":  {"api.h": API_PRE, "gen/m.h": "#define GEN(x) x\n",
             "a.cpp": '#include "api.h"\n#include "gen/m.h"\nGEN(int legacy::q() { return 1; })\n' + MV_PRE},
    "post_move": {"api.h": API_MOVE, "gen/m.h": "#define GEN(x) x\n",
             "a.cpp": '#include "api.h"\n#include "gen/m.h"\nGEN(int legacy::q() { return 1; })\n' + MV_POST},
    "post_other": {"api.h": API_MOVE, "gen/m.h": "#define GEN(x) x\n",
             "a.cpp": '#include "api.h"\n#include "gen/m.h"\nGEN(int acme::q() { return 1; })\n' + MV_POST},
}, expect={"pre": True, "post_move": False, "post_other": True})
# 7a. token pasting in a rebuilt macro makes the qualifier.
std("c07a_rebuilt_paste_makes_qualifier", "gen",
    "#define DEFP(a) int a##cy::q() { return 1; }\n", "DEFP(lega)")
# 7b. token pasting in an OWNED macro makes the qualifier: a refusal (no edit
#     of a pasted token); the stay image is what a pin gives.
std("c07b_owned_paste_makes_qualifier", "own",
    "#define DEFP(a) int a##cy::q() { return 1; }\n", "DEFP(lega)")
# 7c. a pasted NAME inside an owned opening: the binding is the owned opening; it moves.
case("c07c_rebuilt_paste_makes_name_in_owned_opening", {
    "pre":  {"gen/m.h": "#define DECLP(n) int n##_x();\n",
             "a.cpp": '#include "gen/m.h"\nnamespace legacy { DECLP(q) int u() { return q_x(); } }\nint legacy::q_x() { return 1; }\n'},
    "post_move": {"gen/m.h": "#define DECLP(n) int n##_x();\n",
             "a.cpp": '#include "gen/m.h"\nnamespace acme { DECLP(q) int u() { return q_x(); } }\nint acme::q_x() { return 1; }\n'},
}, expect={"pre": True, "post_move": True})
# 8. stringised: no declaration, no reference; the string keeps its bytes.
case("c08_stringised_name_is_no_declaration", {
    "pre":  {"api.h": API_PRE, "gen/m.h": "#define STR(x) #x\n",
             "a.cpp": '#include "api.h"\n#include "gen/m.h"\nconst char* s = STR(legacy::q);\nstatic_assert(sizeof(STR(legacy::q)) == 10);\n'},
    "post_move": {"api.h": API_MOVE, "gen/m.h": "#define STR(x) #x\n",
             "a.cpp": '#include "api.h"\n#include "gen/m.h"\nconst char* s = STR(legacy::q);\nstatic_assert(sizeof(STR(legacy::q)) == 10);\n'},
}, expect={"pre": True, "post_move": True})
# 4. the reverse: name in the rebuilt body, qualifier from an owned argument.
REV = "#define DEFQ(ns) int ns::q() { return 1; }\n"
case("c04_rebuilt_fnlike_name_in_body_qualifier_from_arg", {
    "pre":       {"api.h": API_PRE,  "gen/m.h": REV, "a.cpp": '#include "api.h"\n#include "gen/m.h"\nDEFQ(legacy)\n' + MV_PRE},
    "post_move": {"api.h": API_MOVE, "gen/m.h": REV, "a.cpp": '#include "api.h"\n#include "gen/m.h"\nDEFQ(legacy)\n' + MV_POST},
    "post_other":{"api.h": API_MOVE, "gen/m.h": REV, "a.cpp": '#include "api.h"\n#include "gen/m.h"\nDEFQ(acme)\n' + MV_POST},
    "post_stay": {"api.h": API_STAY, "gen/m.h": REV, "a.cpp": '#include "api.h"\n#include "gen/m.h"\nDEFQ(legacy)\n' + MV_POST},
}, expect={"pre": True, "post_move": False, "post_other": True, "post_stay": True})
# read-only twins
std("c09_readonly_macro_whole_definition", "dep",
    "#define DEF_Q int legacy::q() { return 1; }\n", "DEF_Q")
std("c10_readonly_macro_qualifier_only", "dep",
    "#define LNS legacy::\n", "int LNS q() { return 1; }")
std("c10b_readonly_fnlike_qualifier_in_body", "dep",
    "#define DEFN(n) int legacy::n() { return 1; }\n", "DEFN(q)")
std("c10c_readonly_paste_makes_qualifier", "dep",
    "#define DEFP(a) int a##cy::q() { return 1; }\n", "DEFP(lega)")
# 11. the OPENING is spelled in a rebuilt macro, expanded in an owned header.
G = "#define GEN_DECLS namespace legacy { int g(); }\n#define LEGACY_NAME legacy\n"
case("c11_rebuilt_macro_spells_the_opening", {
    "pre": {"gen/m.h": G, "a.h": '#include "gen/m.h"\nGEN_DECLS\nnamespace LEGACY_NAME { int h(); }\nnamespace legacy { int mv(); inline int use() { return g() + h(); } }\n',
            "a.cpp": '#include "a.h"\nint main() { return legacy::use(); }\n'},
    # expansion-file reading: g and h "move", nothing can rewrite the macro text
    "post_move": {"gen/m.h": G, "a.h": '#include "gen/m.h"\nGEN_DECLS\nnamespace LEGACY_NAME { int h(); }\nnamespace acme { int mv(); inline int use() { return g() + h(); } }\n',
            "a.cpp": '#include "a.h"\nint main() { return acme::use(); }\n'},
    # the design: g and h are S1g, references to them are requalified
    "post_stay": {"gen/m.h": G, "a.h": '#include "gen/m.h"\nGEN_DECLS\nnamespace LEGACY_NAME { int h(); }\nnamespace acme { int mv(); inline int use() { return legacy::g() + legacy::h(); } }\n',
            "a.cpp": '#include "a.h"\nint main() { return acme::use(); }\n'},
}, expect={"pre": True, "post_move": False, "post_stay": True})
# 12. the kept shapes (fixtures of the kept tests): they must be valid C++.
K = """namespace other { int o; }
namespace legacy {
static union { int kau; };
struct { int ksf; } kso;
namespace { union { int kau2; }; int kl; using namespace ::other; using ::other::o; }
struct KB { int b; };
struct KD : KB { using KB::b; };
enum class KE { ka, kb };
using enum KE;
template <class T> struct KS { template <class U> int mt() { return 0; } };
template struct KS<int>;
template int KS<int>::mt<int>();
extern "C" { int kc(); }
}
"""
case("c12_kept_shapes_in_rebuilt_root", {
    "pre": {"gen/k.h": K, "a.cpp": '#include "gen/k.h"\nnamespace legacy { int mv() { return kau + kau2 + kl + o + (int)ka; } }\n'},
    "post_stay": {"gen/k.h": K, "a.cpp": '#include "gen/k.h"\nnamespace acme { int mv() { return legacy::kau + legacy::kau2 + legacy::kl + legacy::o + (int)legacy::ka; } }\n'},
}, expect={"pre": True, "post_stay": True})
# 13. N1: an owned header reached only through a read-only header.
RO = '#include "../own/viaro.h"\ninline int ro() { return legacy::d3(); }\n'
case("c13_owned_header_only_through_readonly", {
    "pre": {"dep/ro.h": RO, "own/viaro.h": "namespace legacy { int d3(); }\n",
            "a.cpp": '#include "dep/ro.h"\nnamespace legacy { int d3() { return 3; } int mv() { return d3(); } }\n'},
    # d3 moves: the read-only text that names legacy::d3 breaks
    "post_move": {"dep/ro.h": RO, "own/viaro.h": "namespace acme { int d3(); }\n",
            "a.cpp": '#include "dep/ro.h"\nnamespace acme { int d3() { return 3; } int mv() { return d3(); } }\n'},
    # d3 stays (S1, by inclusion); mv moves
    "post_stay": {"dep/ro.h": RO, "own/viaro.h": "namespace legacy { int d3(); }\n",
            "a.cpp": '#include "dep/ro.h"\nnamespace legacy { int d3() { return 3; } }\nnamespace acme { int mv() { return legacy::d3(); } }\n'},
}, expect={"pre": True, "post_move": False, "post_stay": True})

def main():
    out = []
    bad = 0
    for name in sorted(CASES):
        images, flags, expect = CASES[name]
        for img in sorted(images):
            d = os.path.join(ROOT, name, img)
            for rel, text in images[img].items():
                p = os.path.join(d, rel)
                os.makedirs(os.path.dirname(p), exist_ok=True)
                with open(p, "w") as f: f.write(text)
            r = subprocess.run(["/usr/bin/clang++-19", "-std=c++20", "-fsyntax-only", "-Wno-everything", *flags, "a.cpp"],
                               cwd=d, capture_output=True, text=True)
            ok = r.returncode == 0
            first = next((l for l in r.stderr.splitlines() if "error:" in l), "")
            want = expect.get(img)
            mark = "" if want is None or want == ok else "   <-- UNEXPECTED"
            bad += bool(mark)
            out.append(f"{name}/{img}: {'compiles' if ok else 'REJECTED'}{mark}" + (f"\n    {first}" if first else ""))
    text = "\n".join(out) + f"\n\nunexpected: {bad}\n"
    with open(os.path.join(ROOT, "results.txt"), "w") as f: f.write(text)
    sys.stdout.write(text)
main()
