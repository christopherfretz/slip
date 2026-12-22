#!/usr/bin/env python3
"""gen3.py: base (Kiln's), base2 (the loser's alias key is also used by live code: a two-sided key with a place before only),
m3 (Kiln's), f1amb (a friend defined by a class only the loser instantiates makes a later call ambiguous; nothing ever refers to the friend)."""
import pathlib, re, sys
here = pathlib.Path(__file__).parent
sys.path.insert(0, str(here)); import gen
VAL = "struct Value {\n  template <class T, class = enable_if_t<is_small<T>>> Value(T) {}\n};\n"
MAIN = "int main() { ::llvm::raw_ostream OS; return NS::json::quote(OS, (char)120); }\n"
Q = gen.QUOTE.replace("} }", "} // namespace json\n} // namespace NS")
C = {}
C["base"] = (gen.dep("", VAL), '#include "dep/dep.h"\n' + Q % "" + MAIN)
C["base2"] = (gen.dep("", VAL), '#include "dep/dep.h"\n' + Q % "" + "::llvm::enable_if_t<true> *live_use = nullptr;\n" + MAIN)
C["base3"] = (gen.dep("", VAL + "inline enable_if_t<true> *live_use = nullptr;\n"), '#include "dep/dep.h"\n' + Q % "" + MAIN)
C["m3"] = (gen.dep(gen.CV, "struct Value {\n  template <class T, class U = Fwd, class = enable_if_t<complete_v<U> || is_small<T>>> Value(T) {}\n};\n"),
           '#include "dep/dep.h"\n' + gen.QUOTE % "" + gen.FWD + gen.LATER)
C["f1amb"] = (gen.dep("""template <class W> struct Tag {};
template <int M> struct Writer { friend constexpr int flag(Tag<Writer>, long) { return 2; } static constexpr bool ok = true; };
constexpr int flag(Tag<Writer<7>>, char) { return 1; }
template <class W, int = flag(Tag<W>{}, 0)> constexpr int seen(int) { return 1; }
template <class W> constexpr int seen(...) { return 0; }
""", "struct Value {\n  template <class T, class = enable_if_t<Writer<sizeof(T) + 6>::ok>> Value(T) {}\n};\n"),
              '#include "dep/dep.h"\n' + Q % " + 10 * ::llvm::seen<::llvm::Writer<7>>(0)" + MAIN)
for name, (d, a) in C.items():
    for side, ns in (("src", "llvm"), ("post", "mason")):
        r = here / name / side
        (r / "dep").mkdir(parents=True, exist_ok=True)
        (r / "dep/dep.h").write_text(d)
        (r / "a.cpp").write_text(re.sub(r"\bNS\b", ns, a))
    (here / name / "tus.txt").write_text("a.cpp\n")
