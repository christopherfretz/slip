// std: c++20
#include "side.h"
// WP-211 (Q4 meaning change): N::f has `requires C<T>`, friend has `requires D<T>`.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<class T> requires C<T> void f(T);
template<class V> struct S {
#ifdef B
  template<class T> requires D<T> friend void N::f(T);
#else
  template<class T> requires D<T> friend void f(T);
#endif
};
}
