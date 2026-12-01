// std: c++20
#include "side.h"
// PR #61 FR1 (SF-2): found set of `g` in the friend head's requires-clause
// requires-expression moves while the target's does not.
int g(int);
template<class U> requires requires(U a) { g(a); } struct In;
#ifdef B
char g(long);
#endif
template<class W> struct S {
  template<class U> requires requires(U a) { g(a); } friend struct ::In;
};
#ifndef B
char g(long);
#endif
