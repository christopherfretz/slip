# Each case: (dep.h, a.cpp before, a.cpp after, kept lines). dep.h is read-only and the same on both sides.
C = {}
EI = """template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> inline constexpr bool is_small = sizeof(T) < 8;
"""
OS = """struct raw_ostream {
  int last = 0;
  raw_ostream &operator<<(char C) { last = 1; return *this; }
  raw_ostream &operator<<(unsigned char C) { last = 2; return *this; }
};
"""
OSI = """struct raw_ostream {
  int last = 0;
  raw_ostream &operator<<(int C) { last = 2; return *this; }
};
"""
VAL = """struct Value {
  template <class T, class = enable_if_t<is_small<T>>> Value(T) {}
};
inline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }
"""
def dep(stream=OS, json=VAL, extra="", pre="", tail=""):
    return "#pragma once\n" + pre + "namespace llvm {\n" + stream + EI + "namespace json {\n" + json + "} // namespace json\n" + extra + "} // namespace llvm\n" + tail
def main(ns, body, rs="raw_ostream", tail=None, head=""):
    t = tail or "int main() { ::llvm::raw_ostream OS; return NS::json::quote(OS, 'x'); }\n"
    return '#include "dep/dep.h"\n' + head + "namespace %s {\nnamespace json {\n" % ns + body.replace("RS", rs) + "} // namespace json\n} // namespace %s\n" % ns + t.replace("NS", ns)
QUOTE = "int quote(RS &OS, char S) {\n  unsigned char C = S;\n  OS << C;\n  return OS.last;\n}\n"
def both(body, **k): return main("llvm", body, **k), main("mason", body, rs="::llvm::raw_ostream", **k)
MOVE = lambda d, body, **k: (d, *both(body, **k), [])

# the reduced probe, and the reverse direction (the candidate is gained, and loses)
C["base-lost-loser"] = MOVE(dep(), QUOTE)
GAIN = "namespace mason { namespace json {\n%s} }\n"
JV = "using ::llvm::raw_ostream; using ::llvm::enable_if_t; using ::llvm::is_small;\n"
C["base-gained-loser"] = MOVE(dep(json="", tail=GAIN % VAL.replace("raw_ostream", "::llvm::raw_ostream").replace("enable_if_t", "::llvm::enable_if_t").replace("is_small", "::llvm::is_small")), QUOTE)
# the loser is viable through a non-template constructor: nothing derived
C["loser-no-template"] = MOVE(dep(json="struct Value { Value(long) {} };\ninline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }\n"), QUOTE)

# 1 the lost candidate would have been chosen
C["1-lost-was-chosen"] = MOVE(dep(stream=OSI, json=VAL + "inline raw_ostream &operator<<(raw_ostream &OS, unsigned char) { OS.last = 4; return OS; }\n"), QUOTE)
# 2 a gained candidate is chosen
C["2-gained-is-chosen"] = MOVE(dep(stream=OSI, json="", tail=GAIN % "inline ::llvm::raw_ostream &operator<<(::llvm::raw_ostream &OS, unsigned char) { OS.last = 4; return OS; }\n"), QUOTE)
# 3 a gained candidate makes the call ambiguous: ill-formed, and the same under SFINAE
AMB = GAIN % "struct Num { template <class T, class = ::llvm::enable_if_t<::llvm::is_small<T>>> Num(T) {} };\nint pick(const Num &);\n"
C["3-gained-ambiguous"] = (dep(json="struct Val { Val(int) {} };\n", extra="struct Val { Val(int) {} };\nint pick(const Val &);\n", tail=AMB),
  main("llvm", "using ::mason::json::Num;\nint pick(const Val &);\nint quote(raw_ostream &OS, char) { return sizeof(pick(1)) == 4; }\n"),
  main("mason", "int pick(const ::llvm::json::Val &);\nint quote(::llvm::raw_ostream &OS, char) { return sizeof(pick(1)) == 4; }\n"), [])
PRB = """template <class T> T &&dv() noexcept;
template <class S, class T, class = decltype(dv<S &>() << dv<T>())> constexpr int probe(int) { return 1; }
template <class S, class T> constexpr int probe(...) { return 0; }
int quote(RS &OS, char) { return probe<RS, unsigned char>(0); }
"""
C["3b-gained-ambiguous-sfinae"] = MOVE(dep(stream="struct Conv { template <class T, class = decltype(T(0))> Conv(T) {} };\nstruct raw_ostream { int last = 0; raw_ostream &operator<<(const Conv &) { last = 1; return *this; } };\n", json="", tail=GAIN % VAL.replace("raw_ostream", "::llvm::raw_ostream").replace("enable_if_t", "::llvm::enable_if_t").replace("is_small", "::llvm::is_small")), PRB)

C["1b-lost-was-chosen-sfinae"] = MOVE(dep(stream="struct raw_ostream { int last = 0; };\n"), PRB)

# 4 considering the lost candidate instantiates a class that defines a friend a later call finds
FL = """template <int N> struct Flag { friend constexpr int flag(Flag<N>); };
template <int N, int M> struct Writer { friend constexpr int flag(Flag<N>) { return M; } static constexpr bool ok = true; };
template <int N, int = flag(Flag<N>{})> constexpr int seen(int) { return 1; }
template <int N> constexpr int seen(...) { return 0; }
"""
W = "struct Value {\n  template <class T, class = enable_if_t<%s>> Value(T) {}\n};\ninline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }\n"
LATER = QUOTE.replace("return OS.last;", "return OS.last + 10 * ::llvm::seen<0>(0);")
C["4-friend-later-call"] = MOVE(dep(stream=OS + FL, json=W % "Writer<sizeof(T) - 1, 7>::ok"), LATER)
C["4b-friend-later-call-global"] = MOVE(dep(stream=OS + FL, json=W % "Writer<sizeof(T) - 1, 7>::ok"), QUOTE + "constexpr int after = ::llvm::seen<0>(0);\nint got() { return after; }\n", tail="int main() { return NS::json::got(); }\n")
# as 4, by a candidate that fails (the unit PR 367 covers)
C["4c-friend-failed-candidate"] = MOVE(dep(stream=OS + FL, json=W % "!Writer<sizeof(T) - 1, 7>::ok"), LATER)

# 5, 6: the changed row has another, chosen user / no candidate at all. trait<X> reads an ADL call.
TR = "template <class T> using size_of_adl = char[sizeof(adl(T{}))];\ntemplate <class T> inline constexpr bool two = sizeof(size_of_adl<T>) == 2;\n"
ADL = "namespace llvm { template <class T> char adl(T); }\nnamespace mason { namespace json { template <class T> requires(sizeof(T) > 0) short adl(T); } }\n"
V2 = "struct Value {\n  template <class T, class = enable_if_t<(sizeof(size_of_adl<T>) > 0)>> Value(T) {}\n};\ninline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }\n"
OSX = "struct raw_ostream {\n  int last = 0;\n  template <class T> raw_ostream &operator<<(const T &) { last = 2; return *this; }\n};\n"
X = "struct X {};\nint quote(RS &OS, char) {\n  X x;\n  OS << x;\n  return OS.last%s;\n}\n"
C["5-second-chosen-user"] = MOVE(dep(stream=OSX + TR, json=V2, pre=ADL), X % " + 10 * (int)sizeof(::llvm::size_of_adl<X>)")
C["6-no-candidate"] = MOVE(dep(stream=OSX + TR, json="", pre=ADL), X % " + 10 * (int)sizeof(::llvm::size_of_adl<X>)")
C["6b-no-candidate-unused-value"] = MOVE(dep(stream=OSX + TR, json="", pre=ADL), X.replace("  X x;\n", "  X x;\n  using U = ::llvm::size_of_adl<X>;\n") % "")

# 7 the same shape through a conversion function of the operand
SRC = "struct Src {\n  template <class T, class = enable_if_t<is_small<T>>> operator T() const { return T(); }\n};\n"
OSS = OS.replace("};\n", "  raw_ostream &operator<<(const struct Src &) { last = 5; return *this; }\n};\n")
def ei_first(d): return d.replace(EI, "", 1).replace("namespace llvm {\n", "namespace llvm {\n" + EI, 1)
C["7-conversion-function"] = (ei_first(dep(stream=SRC + OSS, json="struct Value { int v; };\ninline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }\n")),
  *both("int quote(RS &OS, char) {\n  ::llvm::Src S;\n  OS << S;\n  return OS.last;\n}\n"), [])
# 8 a function template that fails deduction (PR 367)
C["8-failed-deduction"] = MOVE(dep(json="template <class T, class = enable_if_t<!is_small<T>>> raw_ostream &operator<<(raw_ostream &OS, const T &) { OS.last = 3; return OS; }\n"), QUOTE)
C["8b-viable-template-loser"] = MOVE(dep(json="template <class T, class = enable_if_t<is_small<T>>> raw_ostream &operator<<(raw_ostream &OS, const T &) { OS.last = 3; return OS; }\n"), QUOTE)

# 9 a value memoized when the candidate is considered: complete<Fwd> is read first by the lost candidate
CO = "template <class T, class = void> struct complete { static constexpr bool value = false; };\ntemplate <class T> struct complete<T, decltype(void(sizeof(T)))> { static constexpr bool value = true; };\nstruct Fwd;\ntemplate <class T, class U> inline constexpr bool dep_ok = complete<U>::value || true;\n"
W9 = W % "dep_ok<T, Fwd>"
TAIL9 = "int main() { ::llvm::raw_ostream OS; NS::json::quote(OS, 'x'); return NS::json::later(); }\n"
FW = "} }\nnamespace llvm { struct Fwd { int i; }; }\nnamespace %s { namespace json {\n"
def nine(body): return main("llvm", QUOTE + FW % "llvm" + body, tail=TAIL9), main("mason", QUOTE + FW % "mason" + body, rs="::llvm::raw_ostream", tail=TAIL9)
C["9-constexpr-value"] = (dep(stream=OS + CO, json=W9), *nine("int later() { return ::llvm::complete<::llvm::Fwd>::value; }\n"), ["kept llvm::Fwd"])
C["9b-default-argument"] = (dep(stream=OS + CO, json=W9), *nine("int g(int n = ::llvm::complete<::llvm::Fwd>::value) { return n; }\nint later() { return g(); }\n"), ["kept llvm::Fwd"])
VC = CO.replace("inline constexpr bool dep_ok = complete<U>::value || true", "inline constexpr bool dep_ok = complete_v<U> || true").replace("struct Fwd;\n", "struct Fwd;\ntemplate <class T> inline constexpr bool complete_v = complete<T>::value;\n")
C["9c-variable-template"] = (dep(stream=OS + VC, json=W9), *nine("int later() { return ::llvm::complete_v<::llvm::Fwd>; }\n"), ["kept llvm::Fwd"])

# 10 considering the loser has a run-time effect of its own: reg<T> is instantiated and registers itself before main
REG = "extern int registered;\ntemplate <class T> struct Reg { static int id; static int make() { return ++registered; } };\ntemplate <class T> int Reg<T>::id = Reg<T>::make();\n"
RMAIN = lambda ns: "int llvm::registered = 0;\nint main() { ::llvm::raw_ostream OS; " + ns + "::json::quote(OS, 'x'); return ::llvm::registered; }\n"
def ten(j, q=QUOTE, d=None): return (d or dep(stream=REG + OS, json=j), main("llvm", q, tail=RMAIN("llvm")), main("mason", q, rs="::llvm::raw_ostream", tail=RMAIN("mason")), ["kept llvm::registered"])
C["10-loser-registers"] = ten(W % "(&Reg<T>::id != nullptr)")
SRCR = "struct Src {\n  template <class T, bool B = (&Reg<T>::id != nullptr)> operator T() const { return T(); }\n};\n"
C["10b-conversion-registers"] = ten("", "int quote(RS &OS, char) {\n  ::llvm::Src S;\n  OS << S;\n  return OS.last;\n}\n", dep(stream=REG + SRCR + OSS, json="struct Value { int v; };\ninline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }\n"))

# 7b as 7, but the alias arguments name T, so its key is the lost candidate's alone
C["7b-conversion-own-key"] = (C["7-conversion-function"][0].replace("class = enable_if_t<is_small<T>>> operator T", "class = enable_if_t<is_small<T>, T>> operator T"), *C["7-conversion-function"][1:])
# 11 the loser's trait is a variable template over a class template (the original's chain, reduced), lost and with a second, live user
TV = "template <class T> struct trait : enable_if<true, T> { static constexpr bool value = true; };\ntemplate <class T> using trait_t = typename enable_if<trait<T>::value, T>::type;\ntemplate <class T> inline constexpr bool inner_v = sizeof(trait_t<T>) > 0 && trait<T>::value;\ntemplate <class T> inline constexpr bool outer_v = inner_v<T> && sizeof(T) < 8;\n"
def el(q): return (dep(json=VAL.replace("is_small<T>", "outer_v<T>")).replace("namespace json {", TV + "namespace json {", 1), *both(q), [])
C["11-variable-template-loser"] = el(QUOTE)
C["11b-variable-template-live-user"] = el(QUOTE + "int more() { return ::llvm::outer_v<unsigned char> ? 0 : 1; }\n")

# 11c the original's InOutcome seeds: a base-clause key placed at a name inside a variable template's initializer
TC = "template <bool B> struct bool_ { static constexpr bool value = B; };\ntemplate <class T> struct trait : bool_<(sizeof(T) == 1)> {};\ntemplate <class T> inline constexpr bool inner_v = trait<T>::value;\ntemplate <class T> inline constexpr bool outer_v = inner_v<T> && sizeof(T) < 8;\n"
def el2(q): return (dep(json=VAL.replace("is_small<T>", "outer_v<T>")).replace("namespace json {", TC + "namespace json {", 1), *both(q), [])
C["11c-variable-template-base-clause"] = el2(QUOTE)
C["11d-base-clause-live-user"] = el2(QUOTE + "int more() { return ::llvm::outer_v<unsigned char> ? 0 : 1; }\n")
