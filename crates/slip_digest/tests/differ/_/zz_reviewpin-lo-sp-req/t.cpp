// std: c++20
#include "side.h"
// Review of PR #61: spelling rule 13 at a friend template head (found set of
// g in the friend's own head moves; the target's does not).
template<class X, bool Flag> concept CB = Flag;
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
