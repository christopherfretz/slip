// std: c++20
#include "side.h"
// PR #61 FR1 (SF-2): friend class template head forms with type-constraints
// holding requires-expressions (qualified member, global-qualified, unqualified
// of non-template S, namespace-scope, and uninstantiated enclosing class
// template) exercising the left-out invariant and reach gate.
template<class X, bool Flag> concept CB = Flag;
template<class U, CB<requires(U a, U b) { a + b; }> V> struct GIn;
namespace N {
template<class U, CB<requires(U a, U b) { a + b; }> V> struct NIn;
}
struct O {
  template<class U, CB<requires(U a, U b) { a + b; }> V> struct In;
  struct SN {
    template<class U, CB<requires(U a, U b) { a + b; }> V> friend struct In;
  };
  template<class W> struct S {
    template<class U, CB<requires(U a, U b) { a + b; }> V> friend struct O::In;
    template<class U, CB<requires(U a, U b) { a + b; }> V> friend struct ::GIn;
    template<class U, CB<requires(U a, U b) { a + b; }> V> friend struct N::NIn;
  };
};
O::S<char> inst;
template<class T> struct OT {
  template<class U, CB<requires(T a, U b) { a + b; }> V>
    requires requires(T a, U b) { a == b; }
  struct In;
  template<class W> struct S {
#ifdef B
    template<class U, CB<requires(T a, U b) { a + b; }> V>
      requires requires(T a, U b) { a == b; }
    friend struct OT::In;
#else
    template<class U, CB<requires(T a, U b) { a + b; }> V>
      requires requires(T a, U b) { a == b; }
    friend struct In;
#endif
  };
};
