// std: c++20
#include "side.h"
// Review of PR #61: own_spelling left-out invariant variant (constr-qual).
template<class X, bool Flag> concept CB = Flag;
struct O {
  template<class U, CB<requires(U a, U b) { a + b; }> V> struct In;
  template<class W> struct S {
    template<class U, CB<requires(U a, U b) { a + b; }> V> friend struct O::In;
  };
};
O::S<char> inst;
