// std: c++20
#include "side.h"
// WP-211 (include-mid-head variant): member form with #include mid-head.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
template<class T> struct O {
  template<class U> requires C<U> && D<U> struct In;
  template<class V> struct S {
#ifdef B
    template<class U> requires C<U>
#include "mid.h"
    friend struct O::In;
#else
    template<class U> requires C<U>
#include "mid.h"
    friend struct In;
#endif
  };
};
