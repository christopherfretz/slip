#!/usr/bin/env python3
"""gen.py: writes case dirs <case>/{src,post}/{dep/dep.h,a.cpp} from Kiln's programs (design/wp-5540 be70e8b0c),
split into a read-only header (the first namespace llvm block) and the owned a.cpp. NS = llvm before, mason after."""
import pathlib, sys
here = pathlib.Path(__file__).parent
HEAD = """struct raw_ostream {
  int last = 0;
  raw_ostream &operator<<(char C) { last = 1; return *this; }
  raw_ostream &operator<<(unsigned char C) { last = 2; return *this; }
};
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> inline constexpr bool is_small = sizeof(T) < 8;
"""
OP = "inline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }\n"
def dep(extra, value): return "#pragma once\nnamespace llvm {\n" + HEAD + extra + "namespace json {\n" + value + OP + "} // namespace json\n} // namespace llvm\n"
QUOTE = """namespace NS {
namespace json {
int quote(::llvm::raw_ostream &OS, char S) {
  unsigned char C = S;
  OS << C;
  return OS.last%s;
}
} }
"""
LATER = """namespace NS { namespace json {
int later() { return ::llvm::complete_v<::llvm::Fwd>; }
} // namespace json
} // namespace NS
int main() { ::llvm::raw_ostream OS; NS::json::quote(OS, (char)120); return NS::json::later(); }
"""
FWD = "namespace llvm { struct Fwd { int i; }; }\n"
CV = "struct Fwd;\ntemplate <class T> inline constexpr bool complete_v = requires { sizeof(T); };\n"
C = {}
# m1e: not viable candidate first instantiates complete_v<Fwd>
C["m1e"] = (dep(CV + "template <class T, class U> inline constexpr bool dep_ok = complete_v<U>;\n",
                "struct Value {\n  template <class T, class = enable_if_t<dep_ok<T, Fwd>>> Value(T) {}\n};\n"), {},
            '#include "dep/dep.h"\n' + QUOTE % "" + FWD + LATER)
# m2: viable loser, no key
C["m2"] = (dep(CV + "template <class T, class U> inline constexpr bool dep_ok = complete_v<U> || true;\n",
               "struct Value {\n  template <class T, class U = Fwd, bool B = complete_v<U>> Value(T) {}\n};\n"), {},
           '#include "dep/dep.h"\n' + QUOTE % "" + FWD + LATER)
# the same two with Fwd's definition in a second read-only header (what a migration of owned code can meet)
for k in ("m1e", "m2"):
    d, _, a = C[k]
    C[k + "h"] = (d, {"fwd.h": "#pragma once\n" + FWD}, a.replace(FWD, '#include "dep/fwd.h"\n'))
# f1: friend injection
C["f1"] = (dep("""template <int N> struct Flag { friend constexpr int flag(Flag<N>); };
template <int N, int M> struct Writer : enable_if<true, char[M]> { friend constexpr int flag(Flag<N>) { return M; } static constexpr bool ok = true; };
template <int N, int = flag(Flag<N>{})> constexpr int seen(int) { return 1; }
template <int N> constexpr int seen(...) { return 0; }
""", "struct Value {\n  template <class T, class = enable_if_t<!Writer<sizeof(T) - 1, 7>::ok>> Value(T) {}\n};\n"), {},
           '#include "dep/dep.h"\n' + (QUOTE % " + 10 * ::llvm::seen<0>(0)").replace("} }", "} // namespace json\n} // namespace NS") +
           "int main() { ::llvm::raw_ostream OS; return NS::json::quote(OS, (char)120); }\n")
import re
if __name__ != "__main__": sys.argv = sys.argv[:1]; C = {}
for name, (d, more, a) in C.items():
    if sys.argv[1:] and name not in sys.argv[1:]: continue
    for side, ns in (("src", "llvm"), ("post", "mason")):
        r = here / name / side
        (r / "dep").mkdir(parents=True, exist_ok=True)
        (r / "dep/dep.h").write_text(d)
        for f, t in more.items(): (r / "dep" / f).write_text(t)
        (r / "a.cpp").write_text(re.sub(r"\bNS\b", ns, a))
    (here / name / "tus.txt").write_text("a.cpp\n")
    print("wrote", name)
