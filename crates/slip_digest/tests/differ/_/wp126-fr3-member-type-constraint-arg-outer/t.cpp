#include "side.h"
// WP-126 FR3 negative: the type-constraint argument names the
// enclosing `S`'s parameter `V` on side B, the friend's own `U` on side A.
template<class T, class U> concept Same = __is_same(T, U);
template<class T> struct O {
  template<class U, Same<U> W> struct In;
  template<class V> struct S {
#ifdef B
    template<class U, Same<V> W> friend struct O::In;
#else
    template<class U, Same<U> W> friend struct O::In;
#endif
  };
};
