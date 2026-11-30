// std: c++20
#include "side.h"
// Review of PR #61: own_spelling left-out invariant variant (constr-sizeof).
template<class X, bool Flag> concept CB = Flag;
struct O {
  template<class U, CB<(sizeof(U) > 0)> V> struct In;
  template<class W> struct S {
    template<class U, CB<(sizeof(U) > 0)> V> friend struct In;
  };
};
O::S<char> inst;
