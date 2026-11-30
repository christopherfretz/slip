// std: c++20
#include "side.h"
// Review of PR #61: own_spelling left-out invariant variant (reqonly).
template<class X, bool Flag> concept CB = Flag;
struct O {
  template<class U> requires requires(U a, U b) { a == b; } struct In;
  template<class W> struct S {
    template<class U> requires requires(U a, U b) { a == b; } friend struct In;
  };
};
O::S<char> inst;
