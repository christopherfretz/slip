// std: c++20
#include "side.h"
// WP-126 FR2 adversarial sweep (Axis 3 - deeply nested template + instantiation):
// 3-level nested class templates Outer<T>::Mid<U>::Inner<V> with friend class template
// having TTP + nested default args referencing depths 0/1/own + requires clause,
// instantiated on both sides.
template<class P, class Q, class R> concept C3 = sizeof(P) + sizeof(Q) + sizeof(R) > 0;
template<class P, class Q, class R> struct Box3 {};
template<class T> struct Outer {
  template<class U> struct Mid {
    template<class W = int, template<class = T, class = U, class = W> class TT = Box3>
      requires C3<T, U, W>
    struct Target;
    template<class V> struct Inner {
#ifdef B
      template<class W, template<class, class, class> class TT>
        requires C3<T, U, W>
      friend struct Mid::Target;
#else
      template<class W, template<class, class, class> class TT>
        requires C3<T, U, W>
      friend struct Target;
#endif
    };
  };
};
Outer<int>::Mid<long>::Inner<short> inst;
