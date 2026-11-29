// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 3 - constrained param with RequiresExpr):
// friend class template head whose type-constraint AND requires-clause hold
// RequiresExprs referencing outer and own template parameters, instantiated.
template<class X, bool Flag> concept CB = Flag;
template<class T> struct O {
  template<class U, CB<requires(T a, U b) { a + b; }> V>
    requires requires(T a, U b) { a == b; }
  struct In;
  template<class W> struct S {
#ifdef B
    template<class U, CB<requires(T a, U b) { a + b; }> V>
      requires requires(T a, U b) { a == b; }
    friend struct O::In;
#else
    template<class U, CB<requires(T a, U b) { a + b; }> V>
      requires requires(T a, U b) { a == b; }
    friend struct In;
#endif
  };
};
O<int>::S<char> inst;
