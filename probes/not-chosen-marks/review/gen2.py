#!/usr/bin/env python3
"""gen2.py: review variants of Kiln's m2 (a viable, not chosen candidate is the first to form a memoized result that live code reads later).
Each: EXTRA (dep.h, namespace llvm), the default template argument of the losing constructor, the expression later() returns."""
import pathlib, re, sys
here = pathlib.Path(__file__).parent
sys.path.insert(0, str(here)); import gen
V = {}
# concept satisfaction (kept at first check)
V["vconcept"] = ("struct Fwd;\ntemplate <class T> concept Complete = requires { sizeof(T); };\n", "bool B = Complete<U>", "::llvm::Complete<::llvm::Fwd>")
# class definition, one point of instantiation in the unit: read as well-formed on both sides
V["vclass"] = ("struct Fwd;\ntemplate <class T> struct Probe { enum { v = requires { sizeof(T); } }; };\n", "int B = Probe<U>::v", "::llvm::Probe<::llvm::Fwd>::v")
# static data member of a class template
V["vsmem"] = ("struct Fwd;\ntemplate <class T> struct SM { static constexpr bool v = requires { sizeof(T); }; };\n", "bool B = SM<U>::v", "::llvm::SM<::llvm::Fwd>::v")
# constexpr function template body
V["vfn"] = ("struct Fwd;\ntemplate <class T> constexpr bool probe() { return requires { sizeof(T); }; }\n", "bool B = probe<U>()", "::llvm::probe<::llvm::Fwd>()")
# exception specification
V["vnoex"] = ("struct Fwd;\ntemplate <class T> void g() noexcept(requires { sizeof(T); });\n", "bool B = noexcept(g<U>())", "noexcept(::llvm::g<::llvm::Fwd>())")
# default argument
V["vdefarg"] = ("struct Fwd;\ntemplate <class T> constexpr int h(int x = requires { sizeof(T); }) { return x; }\n", "int B = sizeof(h<U>())", "::llvm::h<::llvm::Fwd>()")
# default member initializer
V["vdmi"] = ("struct Fwd;\ntemplate <class T> struct D { int x = requires { sizeof(T); }; };\n", "int B = sizeof(D<U>{})", "::llvm::D<::llvm::Fwd>{}.x")
# return type deduction
V["vauto"] = ("struct Fwd;\ntemplate <bool> struct Sz { char c[1]; }; template <> struct Sz<true> { char c[2]; };\ntemplate <class T> auto pick() { return Sz<requires { sizeof(T); }>{}; }\n", "int B = sizeof(pick<U>())", "sizeof(::llvm::pick<::llvm::Fwd>()) - 1")
# lambda in a class template member: closure type per specialization
V["vlambda"] = ("struct Fwd;\ntemplate <class T> struct L { static constexpr auto f = [] { return requires { sizeof(T); }; }; };\n", "bool B = L<U>::f()", "::llvm::L<::llvm::Fwd>::f()")
# well-formed: a class whose one point of instantiation decides what argument-dependent lookup sees (internal linkage, so [temp.dep.candidate] has no say)
V["vadl"] = ("struct Fwd {};\nint pickf(...);\ntemplate <class T> struct Pk { enum { v = sizeof(pickf(T())) == 1 }; };\n", "int B = Pk<U>::v", "::llvm::Pk<::llvm::Fwd>::v")
for name, (extra, targ, ret) in V.items():
    if sys.argv[1:] and name not in sys.argv[1:]: continue
    d = gen.dep(extra, "struct Value {\n  template <class T, class U = Fwd, %s> Value(T) {}\n};\n" % targ)
    mid = "namespace llvm { static char pickf(Fwd); }\n" if name == "vadl" else gen.FWD
    a = '#include "dep/dep.h"\n' + gen.QUOTE % "" + mid + gen.LATER.replace("::llvm::complete_v<::llvm::Fwd>", ret)
    for side, ns in (("src", "llvm"), ("post", "mason")):
        r = here / name / side
        (r / "dep").mkdir(parents=True, exist_ok=True)
        (r / "dep/dep.h").write_text(d)
        (r / "a.cpp").write_text(re.sub(r"\bNS\b", ns, a))
    (here / name / "tus.txt").write_text("a.cpp\n")
