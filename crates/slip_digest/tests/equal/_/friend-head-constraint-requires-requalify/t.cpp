// std: c++20
#include "side.h"
// PR #61 FR1 (SF-2): friend class template head whose type-constraint and
// requires-clause hold requires-expressions, requalified in a non-template
// enclosing class and instantiated.
template<class X, bool Flag> concept CB = Flag;
struct O {
  template<class U, CB<requires(U a, U b) { a + b; }> V>
    requires requires(U a, U b) { a == b; }
  struct In;
  template<class W> struct S {
#ifdef B
    template<class U, CB<requires(U a, U b) { a + b; }> V>
      requires requires(U a, U b) { a == b; }
    friend struct O::In;
#else
    template<class U, CB<requires(U a, U b) { a + b; }> V>
      requires requires(U a, U b) { a == b; }
    friend struct In;
#endif
  };
};
O::S<char> inst;
