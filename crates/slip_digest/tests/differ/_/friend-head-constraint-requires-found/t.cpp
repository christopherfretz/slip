// std: c++20
#include "side.h"
// PR #61 FR1 (SF-2): found set of `g` in the friend head's type-constraint
// requires-expression moves while the target's does not.
template<class X, bool Flag> concept CB = Flag;
int g(int);
template<class U, CB<requires(U a) { g(a); }> V> struct In;
#ifdef B
char g(long);
#endif
template<class W> struct S {
  template<class U, CB<requires(U a) { g(a); }> V> friend struct ::In;
};
#ifndef B
char g(long);
#endif
