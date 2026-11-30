// std: c++20
#include "side.h"
// WP-3717 variant probe: non-overloadable operators (?:, .*, sizeof, noexcept)
// in a dependent template body plus block-scope extern ADL suppression.
namespace N {
struct S { int x; };
int operator+(S a, S b) { return a.x + b.x; }
int f(S a) { return a.x; }
}
int f(N::S a);
namespace M = N;

template <class T>
int probe(T a, T b, int T::*mp, bool c) {
  extern int f(N::S);
  int r = c ? (a.*mp) : (b.*mp);
  int sz = static_cast<int>(sizeof(a + b));
  bool ne = noexcept(a + b);
  return r + sz + (ne ? 1 : 0) + f(a);
}

#ifdef B
int call(M::S s) { return probe(s, s, &M::S::x, true); }
#else
int call(N::S s) { return probe(s, s, &N::S::x, true); }
#endif
