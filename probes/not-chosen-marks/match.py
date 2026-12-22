# A partial specialization match whose substitution considers the lost candidate.
DEP = """template <bool B, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
namespace llvm {
struct raw_ostream { int n = 0; };
template <class S, class T>
typename enable_if<__is_base_of(raw_ostream, S), S &>::type operator<<(S &&os, const T &v) { return os; }
}
namespace testing {
template <class T> T decl();
struct Os { int n = 0; };
struct Blocker {};
void operator<<(Blocker, Blocker);
template <class T> struct Proxy { const T &v; friend Os &operator<<(Os &s, const Proxy &p) { s.n = 7; return s; } };
template <class T> struct Switch { static const Proxy<T> printable(const T &v) { return {v}; } };
template <class T> decltype(auto) printable(const T &v) { return Switch<T>::printable(v); }
struct ByStream {
  template <class T> static auto print(const T &v, Os *os) -> decltype((void)(*os << testing::printable(v))) { *os << testing::printable(v); }
};
struct ByBytes { template <class T> static void print(const T &, Os *os) { os->n = 1; } };
template <class T, class E, class P, class... Q> struct Find : Find<T, E, Q...> {};
template <class T, class P, class... Q>
struct Find<T, decltype(P::print(decl<const T &>(), nullptr)), P, Q...> { using type = P; };
template <class T> void show(const T &v, Os *os) { Find<T, void, ByStream, ByBytes>::type::print(v, os); }
}
"""
SRC = """#include "dep/dep.h"
namespace %s { struct Cost { int v = 0; }; }
int main() { testing::Os os; %s::Cost c; testing::show(c, &os); return os.n; }
"""
C = {"match-lost-loser": (DEP, SRC % ("llvm", "llvm"), SRC % ("mason", "mason"), [])}
