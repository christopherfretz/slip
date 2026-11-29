import sys
# (name, candidate decl, friend decl (without friend keyword prefix), call)
C = "template<class T> concept C = sizeof(T) > 0;\n"
cases = {
 "noexcept": ("template<class T> constexpr int peek(const T&) noexcept", "template<class T> friend constexpr int {q}peek(const T&)", "N::peek(1)"),
 "headreq_vs_trailing": ("template<class T> requires C<T> constexpr int peek(const T&)", "template<class T> friend constexpr int {q}peek(const T&) requires C<T>", "N::peek(1)"),
 "typeconstraint_vs_headreq": ("template<C T> constexpr int peek(const T&)", "template<class T> requires C<T> friend constexpr int {q}peek(const T&)", "N::peek(1)"),
 "abbrev": ("constexpr int peek(const auto&)", "template<class T> friend constexpr int {q}peek(const T&)", "N::peek(1)"),
 "abbrev_rev": ("template<class T> constexpr int peek(const T&)", "friend constexpr int {q}peek(const auto&)", "N::peek(1)"),
 "ret_auto": ("template<class T> constexpr auto peek(const T&)", "template<class T> friend constexpr int {q}peek(const T&)", "N::peek(1)"),
 "expr_equiv": ("template<int K> constexpr int peek(int(&)[K+1])", "template<int K> friend constexpr int {q}peek(int(&)[1+K])", "N::peek<1>(arr)"),
 "nttp_type": ("template<long K> constexpr int peek(int(&)[K])", "template<int K> friend constexpr int {q}peek(int(&)[K])", "N::peek(arr)"),
 "nttp_auto": ("template<auto K> constexpr int peek(int(&)[K])", "template<int K> friend constexpr int {q}peek(int(&)[K])", "N::peek(arr)"),
 "pack": ("template<class... T> constexpr int peek(const T&...)", "template<class T> friend constexpr int {q}peek(const T&)", "N::peek(1)"),
 "ttp": ("template<template<class> class TT, class T> constexpr int peek(const TT<T>&)", "template<template<class...> class TT, class T> friend constexpr int {q}peek(const TT<T>&)", "N::peek(w)"),
 "default_arg_fn": ("template<class T> constexpr int peek(const T&, int = 1)", "template<class T> friend constexpr int {q}peek(const T&, int)", "N::peek(1)"),
}
body = "{ if constexpr (requires { S<int>::secret; }) return 1; else return 0; }"
for n,(cand, fr, call) in cases.items():
    for side,q in (("A",""),("B","N::")):
        src = C + "namespace N {\ntemplate<class> struct W{};\n" + cand + ";\n"
        src += "template<class V> class S {\n  static constexpr int secret = 7;\n  " + fr.format(q=q) + ";\n};\n" + cand + " " + body.replace("S<T>","S<int>") + "\n"
        src += "}\nint arr[2];\nN::W<int> w;\nconstexpr int r = " + call + ";\nstatic_assert(r == 42);\nint main(){}\n"
        open(f"q4s_{n}_{side}.cpp","w").write(src)
