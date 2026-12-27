from base_cases import *
from base_cases import C as _C
C = {}
DS = lambda extra, w: dep(stream=OS + FL + extra, json=W % w)
VT = "template <class T> inline constexpr bool wv = Writer<sizeof(T) - 1, 7>::ok;\n"
GOT = QUOTE + "constexpr int after = ::llvm::seen<0>(0);\nint got() { return after; }\n"
GT = "int main() { return NS::json::got(); }\n"
# the friend is defined through a variable template, two of them, a constexpr function, a mixture
C["a1-friend-var"] = MOVE(DS(VT, "wv<T>"), LATER)
C["a1g-friend-var-global"] = MOVE(DS(VT, "wv<T>"), GOT, tail=GT)
VT2 = VT + "template <class T> inline constexpr bool ww = wv<T> && true;\n"
C["a2-friend-var-var"] = MOVE(DS(VT2, "ww<T>"), LATER)
FN = "template <class T> constexpr bool wf() { return Writer<sizeof(T) - 1, 7>::ok; }\n"
C["a3-friend-constexpr-fn"] = MOVE(DS(FN, "wf<T>()"), LATER)
C["a4-friend-fn-in-var"] = MOVE(DS(FN + "template <class T> inline constexpr bool wx = wf<T>();\n", "wx<T>"), LATER)
# the later reader is a type only, an array bound, and a variable template of its own
C["a5-reader-is-a-type"] = MOVE(DS(VT, "wv<T>"), QUOTE + "using Arr = char[1 + ::llvm::seen<0>(0)];\nint got() { return sizeof(Arr); }\n", tail=GT)
C["a6-reader-is-a-var-template"] = MOVE(DS(VT + "template <int N> inline constexpr int rd = seen<N>(0);\n", "wv<T>"), QUOTE + "int got() { return ::llvm::rd<0>; }\n", tail=GT)
# run-time registration through a variable template's own initializer
C["a7-registers-through-var"] = (dep(stream=REG + "template <class T> inline const bool rv = (&Reg<T>::id != nullptr);\n" + OS, json=W % "(&rv<T> != nullptr)"), main("llvm", QUOTE, tail=RMAIN("llvm")), main("mason", QUOTE, rs="::llvm::raw_ostream", tail=RMAIN("mason")), ["kept llvm::registered"])
RI = "extern int registered;\ntemplate <class T> int rvi = ++registered;\n"
C["a8-registering-var"] = (dep(stream=RI + OS, json=W % "(&rvi<T> != nullptr)"), main("llvm", QUOTE, tail=RMAIN("llvm")), main("mason", QUOTE, rs="::llvm::raw_ostream", tail=RMAIN("mason")), ["kept llvm::registered"])
# a value fixed early by the loser, read through variable templates by a live user on both sides
C["a9-memo-two-vars"] = (dep(stream=OS + VC + "template <class T> inline constexpr int cc = complete_v<T> ? 1 : 0;\n", json=W % "dep_ok<T, Fwd>"), *nine("int later() { return ::llvm::cc<::llvm::Fwd>; }\n"), ["kept llvm::Fwd"])
C["a10-memo-sizeof"] = (dep(stream=OS + VC, json=W % "dep_ok<T, Fwd>"), *nine("template <class T> using A = char[1 + ::llvm::complete_v<T>];\nint later() { return sizeof(A<::llvm::Fwd>) - 1; }\n"), ["kept llvm::Fwd"])
