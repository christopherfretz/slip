// std: c++20
#include "side.h"
// Review of PR #61: own_spelling left-out invariant variant (nsfriend).
template<class X, bool Flag> concept CB = Flag;
template<class U> requires requires(U a, U b) { a == b; } struct In;
template<class W> struct S {
  template<class U> requires requires(U a, U b) { a == b; } friend struct ::In;
};
S<char> inst;
