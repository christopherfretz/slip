// std: c++20
#include "side.h"
// Review of PR #61: own_spelling left-out invariant variant (constr-fn).
template<class X, bool Flag> concept CB = Flag;
template<class U, CB<requires(U a, U b) { a + b; }> V> void ff();
template<class W> struct S {
  template<class U, CB<requires(U a, U b) { a + b; }> V> friend void ff();
};
S<char> inst;
