#include "side.h"
// std: c++20
// WP-218 fix round 2, MF-1 variants (`.build/impl-218-fr2/v/ttp.cpp`,
// V=1, 2, 5, 6; review b L15, L16): class template argument deduction
// through a template template parameter, in a requires-clause's `decltype`,
// of a pack expansion, in a generic lambda, in a default argument, with
// braces, and libc++ 19's `ranges::to` `_Deducer` shape. Clang 19 and
// Kiln agree on every type (`-DPROOF` fails on both). None is refused
// `kiln/var-template-ctad-undeduced`. Same file on both sides: equal.
// `new TT(i)` is in `equal/_/wp218-fr3-new-ttp-over-refused` (former row 81
// refused it in fix round 3; Kiln WP-3880 at pin 7445c40de made it equal).
template <class T> struct H2 { T t; constexpr H2(T x) : t(x) {} };
template <template <class> class TT> auto k(int i) -> decltype(TT(i)) requires (sizeof(decltype(TT(i))) > 0) { return TT(i); }
auto kk = k<H2>(1);
template <template <class...> class TT, class... A> auto mkp(A... a) { return TT(a...); }
auto mp = mkp<H2>(1);
template <template <class> class TT> auto g2() { return [](auto x) { return TT(x); }; }
auto gl = g2<H2>()(1);
template <template <class> class TT> int dflt(decltype(TT(1)) = TT(1)) { return 0; }
int dd = dflt<H2>();
template <template <class> class TT> void g(int i) { (void)TT{i}; }
template <template <class...> class C, class R> struct Deducer {
  static constexpr auto f() {
    if constexpr (requires { C(R{}); }) { using Res = decltype(C(R{})); return Res{0}; } else { return 0; }
  }
};
