// std: c++20
#include "side.h"
// WP-126 FR3 (negative; kills M2): a type-constraint argument naming the
// outer `V` against the head's own `U`.
template<class T, class U> concept Same = __is_same(T, U);
namespace N {
template<class U, Same<U> W> class X;
template<class V> struct S {
#ifdef B
  template<class U, Same<V> W> friend class N::X;
#else
  template<class U, Same<U> W> friend class N::X;
#endif
};
}
