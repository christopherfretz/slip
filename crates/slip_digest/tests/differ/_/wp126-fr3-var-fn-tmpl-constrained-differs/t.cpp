// std: c++20
#include "side.h"
// WP-126 FR3 variant negative: the friend names the other overload (`template<D T>`).
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
template<C T> void f(T);
template<D T> void f(T);
struct S {
#ifdef B
  template<D T> friend void N::f(T);
#else
  template<C T> friend void f(T);
#endif
};
}
