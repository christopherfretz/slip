// std: c++20
#include "side.h"
// WP-126 FR3 variant negative: the friend names the other overload (`D<T>`).
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<class T> requires C<T> void f(T);
template<class T> requires D<T> void f(T);
struct S {
#ifdef B
  template<class T> requires D<T> friend void N::f(T);
#else
  template<class T> requires C<T> friend void f(T);
#endif
};
}
