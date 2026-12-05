// std: c++20
#include "side.h"
// PR #61 FR1 (SF-2): friend function template head with a type-constraint
// holding a requires-expression, instantiated in S<char>, exercising the
// own_spelling left-out invariant on friend function templates.
template<class X, bool Flag> concept CB = Flag;
template<class U, CB<requires(U a, U b) { a + b; }> V> void ff();
template<class W> struct S {
  template<class U, CB<requires(U a, U b) { a + b; }> V> friend void ff();
};
S<char> inst;
