// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): unqualified enclosing-member friend class template where
// both `O::In` and `friend struct In` change `Same<U>` vs `Same<T>` together
// so both sides are valid C++20 even when `O<int>::S<long>` is instantiated
// (`clang++-19 -std=c++20 -DPROOF -fsyntax-only` accepts both sides; `PROOF`
// is guarded until Kiln fixes `Substituter::friend_head` on enclosing-member
// type-constrained friend heads).
template<class X, class Y> concept Same = __is_same(X, Y);
template<class T> struct O {
#ifdef B
  template<class U, Same<T> W> struct In;
#else
  template<class U, Same<U> W> struct In;
#endif
  template<class V> struct S {
#ifdef B
    template<class U, Same<T> W> friend struct In;
#else
    template<class U, Same<U> W> friend struct In;
#endif
  };
};
#ifdef PROOF
O<int>::S<long> inst;
#endif
