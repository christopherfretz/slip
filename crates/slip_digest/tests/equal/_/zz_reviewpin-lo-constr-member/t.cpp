// std: c++20
#include "side.h"
// Review of PR #61: own_spelling left-out invariant variant (constr-member).
template<class X, bool Flag> concept CB = Flag;
template<class W> struct S {
  template<class U, CB<requires(U a, U b) { a + b; }> V> struct In;
};
S<char> inst;
