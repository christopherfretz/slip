// std: c++20
#include "side.h"
// WP-126 FR3 variant negative: the friend names the other overload (`requires D<T>`).
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<class T> void f(T) requires C<T>;
template<class T> void f(T) requires D<T>;
struct S {
#ifdef B
  template<class T> friend void N::f(T) requires D<T>;
#else
  template<class T> friend void N::f(T) requires C<T>;
#endif
};
}
